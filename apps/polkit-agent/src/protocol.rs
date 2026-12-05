//! The line protocol of `polkit-agent-helper-1`.
//!
//! The agent starts `polkit-agent-helper-1 <username>` and writes the cookie as the first line on its
//! stdin. The helper then prints one line per event on stdout:
//!
//! ```text
//! PAM_PROMPT_ECHO_OFF Password:      -> the agent writes the password followed by a newline
//! PAM_PROMPT_ECHO_ON  Login:         -> same, but the answer may be shown
//! PAM_ERROR_MSG <text>               -> shown to the user as an error
//! PAM_TEXT_INFO <text>               -> shown to the user as information
//! SUCCESS                            -> authenticated; the helper has told polkitd
//! FAILURE                            -> wrong password (or other PAM failure); the helper exits
//! ```

/// One parsed line from the helper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelperLine {
    /// Ask for the password; `echo` is true for ECHO_ON prompts.
    Prompt { text: String, echo: bool },
    /// Error text to show.
    Error(String),
    /// Informational text to show.
    Info(String),
    Success,
    Failure,
    /// Anything else (ignored by the agent).
    Other(String),
}

/// Parse one stdout line of the helper.
pub fn parse_line(line: &str) -> HelperLine {
    let line = line.trim_end_matches(['\r', '\n']);
    let (head, rest) = match line.split_once(' ') {
        Some((h, r)) => (h, r),
        None => (line, ""),
    };
    match head {
        "PAM_PROMPT_ECHO_OFF" => HelperLine::Prompt { text: rest.trim().to_string(), echo: false },
        "PAM_PROMPT_ECHO_ON" => HelperLine::Prompt { text: rest.trim().to_string(), echo: true },
        "PAM_ERROR_MSG" => HelperLine::Error(rest.trim().to_string()),
        "PAM_TEXT_INFO" => HelperLine::Info(rest.trim().to_string()),
        "SUCCESS" => HelperLine::Success,
        "FAILURE" => HelperLine::Failure,
        _ => HelperLine::Other(line.to_string()),
    }
}

/// The line to write to the helper for a password answer.
pub fn password_line(password: &str) -> String {
    format!("{}\n", password)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_errors_and_results_are_parsed() {
        assert_eq!(parse_line("PAM_PROMPT_ECHO_OFF Password: \n"), HelperLine::Prompt { text: "Password:".into(), echo: false });
        assert_eq!(parse_line("PAM_PROMPT_ECHO_ON Login:"), HelperLine::Prompt { text: "Login:".into(), echo: true });
        assert_eq!(parse_line("PAM_ERROR_MSG Authentication failure"), HelperLine::Error("Authentication failure".into()));
        assert_eq!(parse_line("PAM_TEXT_INFO hello there"), HelperLine::Info("hello there".into()));
        assert_eq!(parse_line("SUCCESS\n"), HelperLine::Success);
        assert_eq!(parse_line("FAILURE"), HelperLine::Failure);
        assert_eq!(parse_line("weird"), HelperLine::Other("weird".into()));
    }

    #[test]
    fn the_password_is_sent_as_one_line() {
        assert_eq!(password_line("s3cret"), "s3cret\n");
    }
}
