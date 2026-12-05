//! CG6: image, SVG and JSON parsing out of the compositor, into a sandboxed helper process.
//!
//! The compositor runs with DRM master and the input devices; a wallpaper the user picked, or an icon an installed
//! package ships, is data from outside it. A decoder bug, a decompression bomb or an SVG that takes seconds to render
//! must not take the desktop with it. So the compositor reads the file's bytes (I/O only) and sends them to
//! `sankasi-decode` (this crate's binary, /usr/libexec/sankasi/sankasi-decode), which has no file system, no network, no
//! new processes and a memory limit ([`sandbox`]), and answers with raw pixels behind a fixed binary header the
//! compositor reads without any parser. A request that takes too long is killed and the helper started again; a helper
//! that keeps dying is left alone for a while, never restarted in a loop. When there is no answer the caller draws
//! what it draws for a missing file (the plain background, the placeholder icon): never a blank screen.
//!
//! Wire format, little-endian u32 words:
//! request `MAGIC op a b len` then `len` bytes; reply `MAGIC status w h len` then `len` bytes.

#[cfg(feature = "decoders")]
pub mod decoders;
pub mod json;
#[cfg(target_os = "linux")]
pub mod sandbox;

use std::io::{self, Read, Write};

pub const MAGIC: u32 = 0x4345_4443; // "CDEC"

/// The largest request payload (a file's bytes): 64 MiB.
pub const MAX_INPUT: usize = 64 << 20;
/// The largest image the helper makes: 8192 x 8192 pixels (a wallpaper for an 8K screen).
pub const MAX_PIXELS: u64 = 8192 * 8192;
/// The largest icon edge.
pub const MAX_ICON: u32 = 4096;

/// How a picture is placed on the output by the wallpaper ops other than cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FitMode {
    Fit,
    Center,
    Tile,
}

/// What the helper is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Op {
    /// An image file (PNG or JPEG) cover-scaled to `a` x `b`: opaque RGBA, `a * b * 4` bytes, without banding
    /// ([`decoders::cover_scale`]).
    ImageCover = 1,
    /// An image file (PNG or JPEG) fitted to `a` x `b` with the whole picture shown, centred, the rest black
    /// ([`decoders::image_fit`], mode [`FitMode::Fit`]): opaque RGBA.
    ImageFit = 4,
    /// An image file at its own size, centred (cropped when larger than `a` x `b`), the rest black ([`FitMode::Center`]).
    ImageCenter = 5,
    /// An image file at its own size, repeated from the top-left corner ([`FitMode::Tile`]).
    ImageTile = 6,
    /// An SVG document rasterised to fit `a` x `a`: premultiplied RGBA, `a * a * 4` bytes.
    Svg = 2,
    /// A JSON document: its value in the binary form of [`json`] (the compositor parses no JSON text).
    Json = 3,
    /// The helper tries what its sandbox forbids and says what it could do, as text (`open=denied ...`).
    Selftest = 9,
}

impl Op {
    pub fn from_u32(v: u32) -> Option<Op> {
        match v {
            1 => Some(Op::ImageCover),
            4 => Some(Op::ImageFit),
            5 => Some(Op::ImageCenter),
            6 => Some(Op::ImageTile),
            2 => Some(Op::Svg),
            3 => Some(Op::Json),
            9 => Some(Op::Selftest),
            _ => None,
        }
    }
}

/// The helper's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Status {
    Ok = 0,
    /// Not an image of a kind it reads, or broken.
    Refused = 1,
    /// Larger than the limits.
    TooLarge = 2,
    /// An op it does not know.
    Unknown = 3,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u32,
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

fn words<const N: usize>(r: &mut impl Read) -> io::Result<[u32; N]> {
    let mut b = [0u8; 20];
    let b = &mut b[..N * 4];
    r.read_exact(b)?;
    let mut out = [0u32; N];
    for (i, w) in out.iter_mut().enumerate() {
        *w = u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
    }
    Ok(out)
}

fn put(w: &mut impl Write, v: &[u32]) -> io::Result<()> {
    let mut b = Vec::with_capacity(v.len() * 4);
    for x in v {
        b.extend_from_slice(&x.to_le_bytes());
    }
    w.write_all(&b)
}

pub fn write_request(w: &mut impl Write, op: Op, a: u32, b: u32, payload: &[u8]) -> io::Result<()> {
    put(w, &[MAGIC, op as u32, a, b, payload.len() as u32])?;
    w.write_all(payload)?;
    w.flush()
}

/// A request: (op number, a, b, payload); an error when the stream is not this protocol or the payload too large.
pub fn read_request(r: &mut impl Read) -> io::Result<(u32, u32, u32, Vec<u8>)> {
    let [magic, op, a, b, len] = words::<5>(r)?;
    if magic != MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a decode request",
        ));
    }
    if len as usize > MAX_INPUT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "request too large",
        ));
    }
    let mut payload = vec![0u8; len as usize];
    r.read_exact(&mut payload)?;
    Ok((op, a, b, payload))
}

pub fn write_reply(
    w: &mut impl Write,
    status: Status,
    rw: u32,
    rh: u32,
    data: &[u8],
) -> io::Result<()> {
    put(w, &[MAGIC, status as u32, rw, rh, data.len() as u32])?;
    w.write_all(data)?;
    w.flush()
}

/// A reply, checked: the magic, and a length within what any op can answer.
pub fn read_reply(r: &mut impl Read) -> io::Result<Reply> {
    let [magic, status, w, h, len] = words::<5>(r)?;
    if magic != MAGIC || len as u64 > MAX_PIXELS * 4 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a decode reply",
        ));
    }
    let mut data = vec![0u8; len as usize];
    r.read_exact(&mut data)?;
    Ok(Reply { status, w, h, data })
}

pub mod client;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_and_a_reply_round_trip_and_garbage_is_refused() {
        let mut buf = Vec::new();
        write_request(&mut buf, Op::Svg, 48, 0, b"<svg/>").unwrap();
        assert_eq!(
            read_request(&mut &buf[..]).unwrap(),
            (Op::Svg as u32, 48, 0, b"<svg/>".to_vec())
        );
        let mut rep = Vec::new();
        write_reply(&mut rep, Status::Ok, 2, 1, &[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        let r = read_reply(&mut &rep[..]).unwrap();
        assert_eq!((r.status, r.w, r.h, r.data.len()), (0, 2, 1, 8));
        assert!(read_request(&mut &b"GARBAGE-GARBAGE-GARBAGE"[..]).is_err());
        let mut huge = Vec::new();
        put(&mut huge, &[MAGIC, 1, 1, 1, (MAX_INPUT + 1) as u32]).unwrap();
        assert!(
            read_request(&mut &huge[..]).is_err(),
            "no 64 MiB+ allocation on a header's word"
        );
        let mut big = Vec::new();
        put(&mut big, &[MAGIC, 0, 1, 1, u32::MAX]).unwrap();
        assert!(read_reply(&mut &big[..]).is_err());
    }
}
