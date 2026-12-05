//! A connected greetd client: one request, one reply.

use std::os::unix::net::UnixStream;
use std::path::Path;

use crate::codec::{Error, SyncCodec};
use crate::{Request, Response};

/// The environment variable greetd sets to its socket path for the greeter.
pub const GREETD_SOCK_ENV: &str = "GREETD_SOCK";

/// A connection to greetd.
pub struct Client {
    stream: UnixStream,
}

impl Client {
    /// Connect to the socket named by `$GREETD_SOCK`.
    pub fn from_env() -> Result<Self, Error> {
        let path = std::env::var_os(GREETD_SOCK_ENV).ok_or_else(|| {
            Error::Io(std::io::Error::new(std::io::ErrorKind::NotFound, "GREETD_SOCK is not set"))
        })?;
        Self::connect(path)
    }

    /// Connect to greetd at `path`.
    pub fn connect(path: impl AsRef<Path>) -> Result<Self, Error> {
        Ok(Client { stream: UnixStream::connect(path)? })
    }

    /// Wrap an already connected stream.
    pub fn from_stream(stream: UnixStream) -> Self {
        Client { stream }
    }

    /// Send `req` and wait for greetd's reply.
    pub fn request(&mut self, req: &Request) -> Result<Response, Error> {
        req.write_to(&mut self.stream)?;
        Response::read_from(&mut self.stream)
    }

    /// `create_session` for `username`.
    pub fn create_session(&mut self, username: &str) -> Result<Response, Error> {
        self.request(&Request::CreateSession { username: username.to_string() })
    }

    /// `post_auth_message_response`: the answer to the last prompt (`None` for info/error prompts).
    pub fn post_auth_message_response(&mut self, response: Option<String>) -> Result<Response, Error> {
        self.request(&Request::PostAuthMessageResponse { response })
    }

    /// `start_session` with this command line and extra environment.
    pub fn start_session(&mut self, cmd: Vec<String>, env: Vec<String>) -> Result<Response, Error> {
        self.request(&Request::StartSession { cmd, env })
    }

    /// `cancel_session`.
    pub fn cancel_session(&mut self) -> Result<Response, Error> {
        self.request(&Request::CancelSession)
    }

    /// The underlying stream.
    pub fn stream(&mut self) -> &mut UnixStream {
        &mut self.stream
    }
}
