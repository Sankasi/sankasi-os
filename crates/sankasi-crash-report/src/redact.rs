//! BL3296: privacy redaction. Sensitive paths (`/home/<user>/...`, `/root/...`, the person's own home) and the values of secret-looking
//! environment variables (`PASSWORD`, `TOKEN`, ...) become `[REDACTED]` before a report is shown or sent; the user name and host name are
//! redacted wherever they stand alone. The preview shows at most 500 lines; "Show redacted content" shows the original with a warning.

pub const REDACTED: &str = "[REDACTED]";
pub const MAX_PREVIEW_LINES: usize = 500;
pub const SHOW_REDACTED_WARNING: &str = "This shows content that was redacted. It may contain personal information or secrets and is never sent.";

/// Names whose value is a secret: any variable name containing one of these (case-insensitive).
const SECRET_WORDS: [&str; 9] = ["PASSWORD", "PASSWD", "TOKEN", "SECRET", "KEY", "CREDENTIAL", "AUTH", "COOKIE", "SESSION"];

/// What is personal on this computer.
#[derive(Clone, Debug, Default)]
pub struct Context {
    pub home: Option<String>,
    pub username: Option<String>,
    pub hostname: Option<String>,
}

impl Context {
    pub fn from_env() -> Context {
        let home = std::env::var("HOME").ok().filter(|h| h.len() > 1);
        let username = std::env::var("USER").or_else(|_| std::env::var("LOGNAME")).ok().filter(|u| u.len() > 1 && u != "root");
        let hostname = std::fs::read_to_string("/etc/hostname").ok().map(|h| h.trim().to_string()).filter(|h| h.len() > 1);
        Context { home, username, hostname }
    }
}

/// The text with its redactions, and how many there were.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Redacted {
    pub text: String,
    pub count: usize,
}

fn is_path_end(c: char) -> bool {
    c.is_whitespace() || matches!(c, '"' | '\'' | '`' | ')' | ']' | '>' | ',' | ';')
}

fn secret_name(name: &str) -> bool {
    let up = name.to_ascii_uppercase();
    SECRET_WORDS.iter().any(|w| up.contains(w))
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-' || c == '.'
}

/// Replace every whole-word occurrence of `needle` (not part of a longer name).
fn replace_word(line: &str, needle: &str, count: &mut usize) -> String {
    if needle.len() < 2 {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find(needle) {
        let before = rest[..i].chars().next_back();
        let after = rest[i + needle.len()..].chars().next();
        let whole = !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char);
        out.push_str(&rest[..i]);
        if whole {
            out.push_str(REDACTED);
            *count += 1;
        } else {
            out.push_str(needle);
        }
        rest = &rest[i + needle.len()..];
    }
    out.push_str(rest);
    out
}

/// Redact one line.
pub fn redact_line(line: &str, ctx: &Context, count: &mut usize) -> String {
    let mut s = line.to_string();
    // KEY=value (an environment block or a command line): a secret name loses its value
    let mut out = String::with_capacity(s.len());
    for (n, word) in s.split_inclusive(char::is_whitespace).enumerate() {
        let _ = n;
        let (body, tail) = match word.char_indices().rev().find(|(_, c)| !c.is_whitespace()) {
            Some((i, c)) => word.split_at(i + c.len_utf8()),
            None => (word, ""),
        };
        match body.split_once('=') {
            Some((name, value)) if !value.is_empty() && value != REDACTED && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && secret_name(name) => {
                out.push_str(name);
                out.push('=');
                out.push_str(REDACTED);
                out.push_str(tail);
                *count += 1;
            }
            _ => out.push_str(word),
        }
    }
    s = out;
    // "Authorization: Bearer abc", "token: abc" style header lines
    for key in ["authorization:", "bearer "] {
        if let Some(i) = s.to_ascii_lowercase().find(key) {
            let start = i + key.len();
            let rest = &s[start..];
            let skip = rest.len() - rest.trim_start().len();
            let v0 = start + skip;
            let end = s[v0..].find(char::is_whitespace).map(|e| v0 + e).unwrap_or(s.len());
            // "Authorization: Bearer abc": the scheme word stays, the credential goes
            if key == "authorization:" && s[v0..].to_ascii_lowercase().starts_with("bearer ") {
                continue;
            }
            if end > v0 && &s[v0..end] != REDACTED {
                s.replace_range(v0..end, REDACTED);
                *count += 1;
            }
        }
    }
    // paths: the person's home, /home/<user>/..., /root/...: the whole path token
    let mut homes: Vec<String> = vec!["/home/".into(), "/root".into()];
    if let Some(h) = &ctx.home {
        homes.insert(0, h.clone());
    }
    for prefix in homes {
        let mut out = String::with_capacity(s.len());
        let mut rest = s.as_str();
        while let Some(i) = rest.find(&prefix) {
            // not the middle of another path component name
            let before = rest[..i].chars().next_back();
            let ok_start = !before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.');
            let tail = &rest[i..];
            let end = tail.find(is_path_end).unwrap_or(tail.len());
            let candidate = &tail[..end];
            // "/home/" alone, or "/rootfs": not a path of a person
            let real = candidate.len() > prefix.len() || (prefix == "/root" && candidate == "/root") || prefix != "/home/" && prefix != "/root";
            let boundary = prefix != "/root" || tail[prefix.len()..].chars().next().map(|c| c == '/' || is_path_end(c)).unwrap_or(true);
            out.push_str(&rest[..i]);
            if ok_start && real && boundary {
                out.push_str(REDACTED);
                *count += 1;
            } else {
                out.push_str(candidate);
            }
            rest = &tail[end..];
        }
        out.push_str(rest);
        s = out;
    }
    if let Some(u) = &ctx.username {
        s = replace_word(&s, u, count);
    }
    if let Some(h) = &ctx.hostname {
        s = replace_word(&s, h, count);
    }
    s
}

/// Redact a whole report.
pub fn redact(text: &str, ctx: &Context) -> Redacted {
    let mut count = 0;
    let lines: Vec<String> = text.lines().map(|l| redact_line(l, ctx, &mut count)).collect();
    let mut t = lines.join("\n");
    if text.ends_with('\n') {
        t.push('\n');
    }
    Redacted { text: t, count }
}

/// The preview of a report: the redacted text (or, when the person chose to see it, the original with a warning), at most 500 lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub lines: Vec<String>,
    /// the report is longer than the preview
    pub truncated: bool,
    /// how many things were redacted
    pub redactions: usize,
    /// shown while the original is on screen
    pub warning: Option<&'static str>,
}

pub fn preview(original: &str, ctx: &Context, show_redacted: bool) -> Preview {
    let red = redact(original, ctx);
    let source = if show_redacted { original } else { red.text.as_str() };
    let all: Vec<&str> = source.lines().collect();
    Preview {
        truncated: all.len() > MAX_PREVIEW_LINES,
        lines: all.iter().take(MAX_PREVIEW_LINES).map(|l| l.to_string()).collect(),
        redactions: red.count,
        warning: show_redacted.then_some(SHOW_REDACTED_WARNING),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Context {
        Context { home: Some("/home/testuser".into()), username: Some("testuser".into()), hostname: Some("laptop-7".into()) }
    }

    #[test]
    fn the_home_path_and_other_home_paths_become_redacted_and_the_rest_of_the_line_stays() {
        let r = redact("#3 0x1 in open (/home/testuser/projects/secret-plan.txt) at main.c:10\nlibrary /usr/lib/libc.so.6\n/home/other/x.rs and /root/.ssh/id", &ctx());
        assert_eq!(r.text.lines().next().unwrap(), "#3 0x1 in open ([REDACTED]) at main.c:10");
        assert!(!r.text.contains("testuser") && !r.text.contains("secret-plan"));
        assert!(r.text.contains("/usr/lib/libc.so.6"), "system paths are not personal");
        assert_eq!(r.text.lines().nth(2).unwrap(), "[REDACTED] and [REDACTED]");
        assert_eq!(r.count, 3);
    }

    #[test]
    fn secret_environment_values_are_gone_and_ordinary_ones_stay() {
        let r = redact("HOME=/home/testuser PASSWORD=secret LANG=C GITHUB_TOKEN=ghp_abc API_KEY=k1 EDITOR=vim\nAuthorization: Bearer abc123\n", &ctx());
        assert!(!r.text.contains("secret") && !r.text.contains("ghp_abc") && !r.text.contains("k1") && !r.text.contains("abc123"), "{}", r.text);
        assert!(r.text.contains("PASSWORD=[REDACTED]") && r.text.contains("GITHUB_TOKEN=[REDACTED]") && r.text.contains("API_KEY=[REDACTED]"));
        assert!(r.text.contains("LANG=C") && r.text.contains("EDITOR=vim"));
        assert!(r.text.contains("Authorization: Bearer [REDACTED]"), "{}", r.text);
    }

    #[test]
    fn the_user_and_host_name_go_where_they_stand_alone_not_inside_longer_words() {
        let r = redact("user testuser on laptop-7, testuser2 and mylaptop-7x stay", &ctx());
        assert_eq!(r.text, "user [REDACTED] on [REDACTED], testuser2 and mylaptop-7x stay");
    }

    #[test]
    fn the_preview_shows_500_lines_of_the_redacted_text_and_the_toggle_shows_the_original_with_a_warning() {
        let mut report = String::from("HOME=/home/testuser PASSWORD=secret\n");
        for i in 0..600 {
            report.push_str(&format!("frame {i}\n"));
        }
        let p = preview(&report, &ctx(), false);
        assert_eq!(p.lines.len(), 500);
        assert!(p.truncated && p.warning.is_none());
        assert_eq!(p.lines[0], "HOME=[REDACTED] PASSWORD=[REDACTED]");
        assert!(!p.lines.join("\n").contains("secret"));
        assert_eq!(p.redactions, 2);
        let shown = preview(&report, &ctx(), true);
        assert!(shown.lines[0].contains("/home/testuser") && shown.lines[0].contains("secret"));
        assert_eq!(shown.warning, Some(SHOW_REDACTED_WARNING));
    }

    #[test]
    fn redacting_twice_changes_nothing_more() {
        let once = redact("PASSWORD=x /home/testuser/a", &ctx());
        assert_eq!(redact(&once.text, &ctx()).text, once.text);
    }
}
