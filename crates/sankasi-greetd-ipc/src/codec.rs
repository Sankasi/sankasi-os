//! The wire format: a native-endian `u32` byte length, then that many bytes of JSON.

use std::fmt;
use std::io::{self, Read, Write};

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::{Request, Response};

/// Largest message accepted from the peer. greetd messages are a few hundred bytes; this bounds the allocation
/// a broken or hostile peer can cause.
pub const MAX_MESSAGE_LEN: u32 = 1 << 20;

/// A failure to send or receive one message.
#[derive(Debug)]
pub enum Error {
    /// The socket failed.
    Io(io::Error),
    /// The peer closed the connection before a whole message arrived.
    Eof,
    /// The message was not valid JSON for the expected type.
    Json(serde_json::Error),
    /// The announced length is larger than `MAX_MESSAGE_LEN`.
    TooLarge(u32),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "i/o error: {e}"),
            Error::Eof => write!(f, "EOF"),
            Error::Json(e) => write!(f, "serialization error: {e}"),
            Error::TooLarge(n) => write!(f, "message of {n} bytes exceeds the {MAX_MESSAGE_LEN}-byte limit"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            Error::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            Error::Eof
        } else {
            Error::Io(e)
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}

/// Write one framed message.
pub fn write_message<T: Serialize, W: Write + ?Sized>(msg: &T, w: &mut W) -> Result<(), Error> {
    let body = serde_json::to_vec(msg)?;
    let len = u32::try_from(body.len()).map_err(|_| Error::TooLarge(u32::MAX))?;
    if len > MAX_MESSAGE_LEN {
        return Err(Error::TooLarge(len));
    }
    let mut frame = Vec::with_capacity(4 + body.len());
    frame.extend_from_slice(&len.to_ne_bytes());
    frame.extend_from_slice(&body);
    w.write_all(&frame)?;
    w.flush()?;
    Ok(())
}

/// Read one framed message.
pub fn read_message<T: DeserializeOwned, R: Read + ?Sized>(r: &mut R) -> Result<T, Error> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let len = u32::from_ne_bytes(len);
    if len > MAX_MESSAGE_LEN {
        return Err(Error::TooLarge(len));
    }
    let mut body = vec![0u8; len as usize];
    r.read_exact(&mut body)?;
    Ok(serde_json::from_slice(&body)?)
}

/// Blocking send/receive of a greetd message on any byte stream (normally a `UnixStream`).
pub trait SyncCodec: Sized {
    /// Read one message of this type.
    fn read_from<R: Read>(stream: &mut R) -> Result<Self, Error>;
    /// Write this message.
    fn write_to<W: Write>(&self, stream: &mut W) -> Result<(), Error>;
}

impl SyncCodec for Request {
    fn read_from<R: Read>(stream: &mut R) -> Result<Self, Error> {
        read_message(stream)
    }
    fn write_to<W: Write>(&self, stream: &mut W) -> Result<(), Error> {
        write_message(self, stream)
    }
}

impl SyncCodec for Response {
    fn read_from<R: Read>(stream: &mut R) -> Result<Self, Error> {
        read_message(stream)
    }
    fn write_to<W: Write>(&self, stream: &mut W) -> Result<(), Error> {
        write_message(self, stream)
    }
}
