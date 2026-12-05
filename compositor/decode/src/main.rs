//! `sankasi-decode`: the compositor's sandboxed decoder (CG6, see lib.rs). Enters its sandbox before reading
//! anything, then answers requests on stdin until it closes.
use sankasi_decode::{decoders, read_request, write_reply, Op, Status};
use std::io::{self, BufWriter};

fn main() {
    #[cfg(target_os = "linux")]
    let report = sankasi_decode::sandbox::enter();
    let mut input = io::stdin().lock();
    let mut out = BufWriter::new(io::stdout().lock());
    while let Ok((op, a, b, payload)) = read_request(&mut input) {
        let answer = match Op::from_u32(op) {
            Some(Op::ImageCover) => decoders::image_cover(&payload, a, b).map(|px| (a, b, px)),
            Some(Op::ImageFit) => decoders::image_fit(&payload, a, b, sankasi_decode::FitMode::Fit).map(|px| (a, b, px)),
            Some(Op::ImageCenter) => decoders::image_fit(&payload, a, b, sankasi_decode::FitMode::Center).map(|px| (a, b, px)),
            Some(Op::ImageTile) => decoders::image_fit(&payload, a, b, sankasi_decode::FitMode::Tile).map(|px| (a, b, px)),
            Some(Op::Svg) => decoders::svg(&payload, a).map(|px| (a, a, px)),
            Some(Op::Json) => match serde_json::from_slice::<serde_json::Value>(&payload) {
                Ok(v) => {
                    let mut b = Vec::with_capacity(payload.len());
                    sankasi_decode::json::encode(&v, &mut b);
                    Ok((0, 0, b))
                }
                Err(_) => Err(Status::Refused),
            },
            #[cfg(target_os = "linux")]
            Some(Op::Selftest) => {
                Ok((0, 0, sankasi_decode::sandbox::selftest(&report).into_bytes()))
            }
            _ => Err(Status::Unknown),
        };
        let r = match answer {
            Ok((w, h, data)) => write_reply(&mut out, Status::Ok, w, h, &data),
            Err(s) => write_reply(&mut out, s, 0, 0, &[]),
        };
        if r.is_err() {
            return;
        }
    }
}
