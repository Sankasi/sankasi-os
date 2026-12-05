//! A small client for greetd's IPC protocol, written for Sankasi OS (Apache-2.0).
//!
//! greetd listens on the UNIX socket named by `$GREETD_SOCK`. Every message, in both directions, is a 4-byte
//! length in the machine's native byte order followed by that many bytes of UTF-8 JSON. The JSON object carries a
//! `"type"` field in snake_case (`create_session`, `post_auth_message_response`, `start_session`, `cancel_session`;
//! replies `success`, `error`, `auth_message`). See greetd-ipc(7).
//!
//! The greeter drives one session at a time:
//! `create_session` -> zero or more (`auth_message` <- / `post_auth_message_response` ->) -> `success` -> `start_session`.
//! `cancel_session` abandons a session that has not been started.

use serde::{Deserialize, Serialize};

pub mod codec;
pub mod client;

pub use client::Client;

/// What kind of prompt greetd relays from PAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMessageType {
    /// A question whose answer may be shown (for example a user name).
    Visible,
    /// A question whose answer must be hidden (a password).
    Secret,
    /// Information for the user; answer with `None`.
    Info,
    /// An error for the user; answer with `None`.
    Error,
}

/// Why greetd refused a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorType {
    /// Authentication failed (wrong password, locked account ...).
    AuthError,
    /// Any other failure.
    Error,
}

/// A message from the greeter to greetd.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    /// Start authenticating `username`.
    CreateSession { username: String },
    /// Answer the last `auth_message`; `None` for `info` and `error` messages.
    PostAuthMessageResponse { response: Option<String> },
    /// Start the authenticated session with this command line and extra environment (`KEY=value`).
    StartSession {
        cmd: Vec<String>,
        #[serde(default)]
        env: Vec<String>,
    },
    /// Abandon the session being authenticated.
    CancelSession,
}

/// A reply from greetd.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    /// The request succeeded (for `create_session`/`post_auth_message_response`: authentication is complete).
    Success,
    /// The request failed.
    Error { error_type: ErrorType, description: String },
    /// PAM asks something; answer with `post_auth_message_response`.
    AuthMessage { auth_message_type: AuthMessageType, auth_message: String },
}
